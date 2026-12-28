import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';

interface Side {
	source: string;
	name: string;
}
const manifest = JSON.parse(readFileSync(new URL('../build/data/manifest.json', import.meta.url), 'utf8')) as {
	comparisons: { id: string; kind: 'bench' | 'size' | 'compile'; title: string; against: Side; sources: Side[] }[];
};
const comparisons = manifest.comparisons;
/** The areas, each with only its kind's comparisons. */
const areas = [
	{ kind: 'bench', path: 'ratio/bench/', label: 'Benchmark ratios' },
	{ kind: 'size', path: 'ratio/size/', label: 'Size ratios' },
	{ kind: 'compile', path: 'ratio/compile/', label: 'Compile ratios' }
].map((a) => ({ ...a, own: comparisons.filter((c) => c.kind === a.kind) }));
const benches = areas[0].own;
const pathOf = (c: (typeof comparisons)[number]) => areas.find((a) => a.kind === c.kind)!.path;
const titlesOf = (cs: typeof comparisons) => cs.map((c) => `${c.title} vs ${c.against.name}`);
const sourcesOf = (c: (typeof comparisons)[number]) => [...new Set([c.against, ...c.sources].map((s) => s.source))];

const sides = (page: Page) => page.getByTestId('ratio-sides');
const table = (page: Page) => page.getByTestId('ratio-table');
/** The names in the benchmarks' table, sorted. */
const listed = async (page: Page) => (await table(page).locator('tbody th').allInnerTexts()).sort();
/** `35.3×` → 35.3, `9,563,492` → 9563492 */
const number = (written: string) => Number(written.replace(/[×,]/g, ''));

for (const { path, label, own } of areas) {
	test(`${label}: the overview, its page and the menu list its comparisons, and no others`, async ({ page }) => {
		test.skip(!own.length, 'no comparison');
		await page.goto('');
		const beside = page.locator('section', { has: page.getByRole('heading', { name: label, exact: true }) });
		await expect(beside.locator('[data-comparison] .title')).toHaveText(titlesOf(own));

		await page.goto(path);
		await expect(page.getByRole('heading', { level: 1 })).toHaveText(label);
		await expect(page.locator('[data-comparison] .title')).toHaveText(titlesOf(own));

		await page.getByRole('button', { name: 'Performance' }).click();
		const section = page.locator('.menu .section', { has: page.getByRole('link', { name: label, exact: true }) });
		await expect(section.locator('a:not(.heading)')).toHaveText(own.map((c) => c.title));
	});

	test(`${label}: a card opens its comparison, whose crumbs lead back to the list`, async ({ page }) => {
		test.skip(!own.length, 'no comparison');
		await page.goto(path);
		await page.locator('[data-comparison]').first().click();
		await expect(page).toHaveURL(new RegExp(`/${path}${own[0].id}/$`));
		await expect(page.getByRole('heading', { level: 1 })).toHaveText(own[0].title);
		await expect(table(page)).toBeVisible();
		await expect(page.locator('.crumbs a')).toHaveText(['Ratios', label]);
		await page.locator('.crumbs a').last().click();
		await expect(page.locator('[data-comparison] .title')).toHaveText(titlesOf(own));
	});
}

test('the entrance has a section per kind, whose heading opens its list', async ({ page }) => {
	const present = areas.filter((a) => a.own.length);
	test.skip(!present.length, 'no comparison');
	await page.goto('ratio/');
	await expect(page.locator('main h2')).toHaveText(present.map((a) => a.label));
	for (const { label, own } of present) {
		const section = page.locator('main section', { has: page.getByRole('heading', { name: label, exact: true }) });
		await expect(section.locator('[data-comparison] .title')).toHaveText(titlesOf(own));
	}
	await page.getByRole('link', { name: present[0].label, exact: true }).click();
	await expect(page).toHaveURL(new RegExp(`/${present[0].path}$`));
});

// The card's ratios are the collector's, the page's its own: they must agree.
for (const c of comparisons) {
	test(`${c.id}: its page has each side's ratio as its card does, the lowest first`, async ({ page }) => {
		await page.goto(pathOf(c));
		const card = page.locator(`[data-comparison="${c.id}"] [data-side]`);
		await expect(card).toHaveCount(c.sources.length);
		await expect(card.first().locator('.ratio')).toHaveText(/\d×$/);
		const said = await card.evaluateAll((xs) =>
			xs.map((x) => [x.getAttribute('data-side'), x.querySelector('.ratio')?.textContent?.trim()])
		);
		expect(said.map(([, r]) => number(r!))).toEqual(said.map(([, r]) => number(r!)).sort((a, b) => a - b));

		await page.goto(`${pathOf(c)}${c.id}/`);
		const rows = sides(page).locator('tbody tr:not(.ref)');
		await expect(rows).toHaveCount(c.sources.length);
		expect(
			await rows.evaluateAll((xs) =>
				xs.map((x) => [x.getAttribute('data-side'), x.querySelector('td.num')?.textContent?.trim()])
			)
		).toEqual(said);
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
	await page.goto('ratio/bench/suites/');
	await expect(table(page).locator('tbody th')).toHaveCount(18);

	await sides(page).getByRole('button', { name: '3 3', exact: true }).click();
	await expect(page).toHaveURL(/[?&]part=3(&|$)/);
	await expect(table(page).locator('tbody th')).toHaveCount(3);
	expect(await listed(page)).toEqual(['3/16', '3/256', '3/4096']);

	await sides(page).getByRole('button', { name: 'all 18', exact: true }).click();
	await expect(table(page).locator('tbody th')).toHaveCount(18);

	// The other way round, a ratio is its inverse.
	const other = c!.sources[c!.sources.length - 1].name;
	const ratio = async (side: string) =>
		number(await sides(page).locator(`[data-side="${side}"] td.num`).first().innerText());
	const before = await ratio(other);
	await page.getByLabel('compared with').selectOption(other);
	await expect(sides(page).locator('tr.ref')).toContainText(other);
	expect(before * (await ratio(c!.against.name))).toBeCloseTo(1, 1);
});

test('with many parts, a menu picks one instead of a column each', async ({ page }) => {
	test.skip(!comparisons.some((c) => c.id === 'runtime'), 'not the synthetic dataset');
	await page.goto('ratio/bench/runtime/');
	await page.locator('label', { hasText: /^part/ }).locator('select').selectOption('suite3');
	await expect(page).toHaveURL(/[?&]part=suite3(&|$)/);
	await expect(sides(page).locator('thead th').last()).toHaveText(/^suite3 \d+$/);
	expect((await listed(page)).filter((b) => !b.startsWith('suite3/'))).toEqual([]);
});

test("a comparison within one source matches what its patterns' wildcards stand for, at one version", async ({
	page
}) => {
	const within = comparisons.find((c) => c.id === 'route');
	test.skip(!within, 'not the synthetic dataset');
	await page.goto('ratio/bench/route/');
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
	test.skip(!benches.length, 'no comparison');
	await page.setViewportSize({ width: 1280, height: 1600 }); // nothing to scroll: that hides it
	await page.goto(`ratio/bench/${benches[0].id}/`);
	const cell = table(page).locator('td[data-tip]').first();
	const tip = (await cell.getAttribute('data-tip'))!.split('\n');
	expect(tip[2]).toMatch(/: [\d,.]+ instructions$/);
	const lines = page.getByRole('tooltip').locator('div');
	await cell.hover();
	await expect(lines).toHaveText(tip);
	await page.mouse.move(0, 0);
	await expect(lines).toHaveCount(0);
	await cell.locator('a, button').focus();
	await expect(lines).toHaveText(tip);
});

test('with many sides a cell has the ratio or the instructions: a click switches it, the header all of them', async ({
	page
}) => {
	test.skip(!comparisons.some((c) => c.id === 'suites'), 'not the synthetic dataset');
	await page.goto('ratio/bench/suites/');
	const cells = table(page).locator('td[data-tip]');
	const cell = cells.first();
	const [ratio, , own] = (await cell.getAttribute('data-tip'))!.split('\n');
	const instructions = /: ([\d,]+) instructions$/.exec(own)![1];
	const all = () => cells.allInnerTexts();

	await expect(cell).toHaveText(ratio);
	await cell.getByRole('button').click();
	await expect(cell).toHaveText(instructions);
	expect((await all()).filter((x) => !x.includes('×'))).toHaveLength(1);
	await cell.getByRole('button').click();
	await expect(cell).toHaveText(ratio);

	await page.getByRole('button', { name: 'instructions', exact: true }).click();
	await expect(page).toHaveURL(/[?&]show=values(&|$)/);
	await expect(cell).toHaveText(instructions);
	expect((await all()).filter((x) => x.includes('×'))).toEqual([]);

	// A column is sorted by what it has: the first compared side's, after the benchmark's name and the reference.
	await table(page).locator('thead button').nth(2).click();
	await expect(table(page).locator('thead th').nth(2)).toHaveAttribute('aria-sort', 'descending');
	const column = (await table(page).locator('tbody td:nth-child(3)').allInnerTexts()).map(number);
	expect(column).toEqual([...column].sort((a, b) => b - a));

	await page.getByRole('button', { name: 'ratio', exact: true }).click();
	await expect(page).not.toHaveURL(/show=/);
	expect((await all()).filter((x) => !x.includes('×'))).toEqual([]);
});

test("with few sides a cell has both, and its instructions link to the benchmark's history", async ({ page }) => {
	test.skip(!comparisons.some((c) => c.id === 'runtime'), 'not the synthetic dataset');
	await page.goto('ratio/bench/runtime/');
	const cell = table(page).locator('td[data-tip]').first();
	const [ratio, , own] = (await cell.getAttribute('data-tip'))!.split('\n');
	await expect(cell).toHaveText(`${/: ([\d,]+) instructions$/.exec(own)![1]} ${ratio}`);
	await expect(page.getByRole('button', { name: 'ratio', exact: true })).toHaveCount(0);
	await cell.getByRole('link').click();
	await expect(page).toHaveURL(/\/bench\/syn-bench-ts\/\?s=/);
});

test('sizes are compared too, per target', async ({ page }) => {
	test.skip(!comparisons.some((c) => c.id === 'size-targets'), 'not the synthetic dataset');
	await page.goto('ratio/size/size-targets/');
	await expect(page.getByTestId('ratio-lead')).toContainText(/the bytes of x86_64, over \d+ artifacts?\./);
	const cell = table(page).locator('tbody td').first();
	await expect(cell).toHaveText(/^[\d.]+ [KM]B$/);
	await cell.locator('a').click();
	await expect(page).toHaveURL(/\/size\/syn-size\/\?s=/);
});

test('compile times are compared by the whole build, which comes first in the table', async ({ page }) => {
	test.skip(!comparisons.some((c) => c.id === 'features'), 'not the synthetic dataset');
	await page.goto('ratio/compile/features/');
	const lead = page.getByTestId('ratio-lead');
	await expect(lead).toContainText(
		/Without crate-0 takes [\d.]+× the build time of All of it, for the whole build\./,
		{ useInnerText: true }
	);
	const first = table(page)
		.locator('tbody tr', { has: page.locator('th') })
		.first();
	await expect(first.locator('th')).toHaveText('total');
	const [ratio] = (await first.locator('td[data-tip]').getAttribute('data-tip'))!.split('\n');
	await expect(lead).toContainText(ratio);
	await expect(first.locator('td[data-tip] a')).toHaveText(/^[\d,.]+ s$/);
	// Sorting leaves it there.
	await table(page).locator('thead button').first().click();
	await expect(first.locator('th')).toHaveText('total');
});

test('a source reported per target has a column for each, at one version', async ({ page }) => {
	test.skip(!comparisons.some((c) => c.id === 'size-targets'), 'not the synthetic dataset');
	await page.goto('size/syn-size/');
	await page.getByRole('tab', { name: 'Targets' }).click();
	const grid = page.getByTestId('target-grid');
	await expect(grid.locator('thead th')).toHaveText(['artifact', 'aarch64-linux', 'wasm32', 'x86_64-linux']);
	const first = grid.locator('tbody td.num').first();
	await expect(first).toHaveText(/^[\d.]+ [KM]B$/);
	const bytes = await first.innerText();
	await page.getByLabel('metric').selectOption('gzip_bytes');
	await expect(page).toHaveURL(/[?&]targets=gzip_bytes(&|$)/);
	await expect(first).not.toHaveText(bytes);

	// A number without a target has a column of its own, before the targets'.
	await page.goto('bench/syn-bench-ts/');
	await page.getByRole('tab', { name: 'Targets' }).click();
	await expect(grid.locator('thead th')).toHaveText(['benchmark', 'no target', 'aarch64-linux']);
	await expect(
		grid
			.locator('tbody tr', { has: page.locator('td.num') })
			.first()
			.locator('td.num')
	).toHaveText([/^[\d,]+$/, /^[\d,]+$/]);

	// A source without targets has no such tab.
	await page.goto('bench/syn-bench/');
	await expect(page.getByRole('tab', { name: 'History' })).toBeVisible();
	await expect(page.getByRole('tab', { name: 'Targets' })).toHaveCount(0);
});

test("the long table's scrollbars are along what scrolls only, and move it", async ({ page }) => {
	test.skip(!comparisons.some((c) => c.id === 'runtime'), 'not the synthetic dataset');
	await page.setViewportSize({ width: 480, height: 900 });
	await page.goto('ratio/bench/runtime/');
	const across = table(page).getByTestId('scrollbar-x');
	const down = table(page).getByTestId('scrollbar-y');
	await across.scrollIntoViewIfNeeded();
	const corner = (await table(page).locator('thead .pin').boundingBox())!;
	const x = (await across.boundingBox())!;
	const y = (await down.boundingBox())!;
	expect(Math.abs(x.x - (corner.x + corner.width))).toBeLessThanOrEqual(1);
	expect(Math.abs(y.y - (corner.y + corner.height))).toBeLessThanOrEqual(1);
	expect(x.x + x.width).toBeLessThanOrEqual(y.x + 1);
	expect(y.y + y.height).toBeLessThanOrEqual(x.y + 1);

	// Each to its end: the last column, then the last row, which wasn't rendered.
	const names = table(page).locator('tbody th');
	const first = await names.first().innerText();
	await page.mouse.move(x.x + 2, x.y + x.height / 2);
	await page.mouse.down();
	await page.mouse.move(x.x + x.width, x.y + x.height / 2);
	await page.mouse.up();
	const box = table(page).locator('.scroll');
	await expect
		.poll(() => box.evaluate((el) => el.scrollWidth - el.clientWidth - el.scrollLeft))
		.toBeLessThanOrEqual(1);
	await page.mouse.move(y.x + y.width / 2, y.y + 2);
	await page.mouse.down();
	await page.mouse.move(y.x + y.width / 2, y.y + y.height);
	await page.mouse.up();
	await expect(names.first()).not.toHaveText(first);
	const end = await names.last().boundingBox();
	expect(Math.abs(end!.y + end!.height - x.y)).toBeLessThanOrEqual(1);
	await expect(table(page).locator('thead .pin')).toBeInViewport({ ratio: 1 });
});
