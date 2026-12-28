import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';

const manifest = JSON.parse(readFileSync(new URL('../build/data/manifest.json', import.meta.url), 'utf8')) as {
	sources: { id: string; title: string; kind: string; matrix: string | null; status: string }[];
	components: { sources: string[] }[];
	comparisons: { id: string; against: { source: string }; sources: { source: string }[] }[];
};
const sources = manifest.sources.filter((s) => s.kind === 'conformance' && s.status === 'ok');

// A source's card leads to its own page, not to the matrix it shares with others.
for (const s of sources) {
	test(`${s.id}: its card opens its own columns only`, async ({ page }) => {
		await page.goto('conformance/');
		await page.locator(`[data-source="${s.id}"]`).click();
		await expect(page).toHaveURL(new RegExp(`/implementation/${s.id}/$`));
		await expect(page.getByRole('heading', { level: 1 })).toHaveText(s.title);
		const own = page.locator('thead .rollup');
		await expect(own.first()).toBeVisible();
		const mine = await own.count();

		await page.getByRole('link', { name: 'Compare it with the others' }).click();
		await expect(page).toHaveURL(new RegExp(`/conformance/${s.matrix}/$`));
		await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Conformance: ${s.matrix}`);
		await expect(own.first()).toBeVisible();
		const shared = sources.filter((x) => x.matrix === s.matrix).length > 1;
		if (shared) expect(await own.count()).toBeGreaterThan(mine);
		else expect(await own.count()).toBe(mine);
	});
}

// The index has every matrix's sources below it, and leads to the matrix.
test('the index lists the implementations by matrix', async ({ page }) => {
	const all = manifest.sources.filter((s) => s.kind === 'conformance');
	const matrices = [...new Set(all.map((s) => s.matrix!))];
	await page.goto('implementation/');
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Implementations');
	await expect(page.locator('header .entry.active')).toContainText('Testing');
	await expect(page.locator('section[data-matrix]')).toHaveCount(matrices.length);
	for (const m of matrices) {
		const cards = page.locator(`section[data-matrix="${m}"] [data-source]`);
		const ids = all.filter((s) => s.matrix === m).map((s) => s.id);
		await expect(cards).toHaveCount(ids.length);
		expect(await cards.evaluateAll((els) => els.map((el) => (el as HTMLElement).dataset.source))).toEqual(ids);
	}
	await page.locator(`section[data-matrix="${matrices[0]}"] h2 a`).click();
	await expect(page).toHaveURL(new RegExp(`/conformance/${matrices[0]}/$`));
});

// Only what compares a matrix's implementations with each other is below them: not one's numbers with its own, nor
// with those of something that isn't on the matrix.
test("a matrix's comparisons are between its implementations", async ({ page }) => {
	const on = (matrix: string) => {
		const ids = manifest.sources.filter((s) => s.matrix === matrix).map((s) => s.id);
		return manifest.components.filter((c) => c.sources.some((id) => ids.includes(id)));
	};
	await page.goto('implementation/');
	await expect(page.locator('section[data-matrix]').first()).toBeVisible();
	for (const matrix of new Set(sources.map((s) => s.matrix!))) {
		const shown = await page
			.locator(`section[data-matrix="${matrix}"] [data-comparison]`)
			.evaluateAll((els) => els.map((el) => (el as HTMLElement).dataset.comparison));
		const theirs = on(matrix).flatMap((c) => c.sources);
		const expected = manifest.comparisons.filter((c) => {
			const sides = [c.against, ...c.sources].map((s) => s.source);
			return sides.some((s) => s !== sides[0]) && sides.every((s) => theirs.includes(s));
		});
		expect(shown.sort()).toEqual(expected.map((c) => c.id).sort());
	}
});

// A column kept from an earlier version says which commit it was measured at; the others say nothing.
test('a kept column names its commit', async ({ page }) => {
	const index = (id: string) => {
		const read = <T>(p: string) =>
			JSON.parse(readFileSync(new URL(`../build/data/${p}`, import.meta.url), 'utf8')) as T;
		return read<{ versions: { measured?: Record<string, string> }[] }>(
			read<{ sources: { id: string; index: string }[] }>('manifest.json').sources.find((s) => s.id === id)!.index
		);
	};
	const source = sources.find((s) => Object.keys(index(s.id).versions.at(-1)!.measured ?? {}).length);
	test.skip(!source, 'no source has a kept column');
	const kept = Object.values(index(source!.id).versions.at(-1)!.measured!);
	await page.goto(`implementation/${source!.id}/`);
	const marks = page.locator('thead').getByTestId('kept');
	await expect(marks).toHaveCount(kept.length);
	await expect(marks.first()).toHaveAttribute('href', new RegExp(`/commit/${kept[0]}$`));
});

// Scrolled sideways, the columns pass under the features' names, not over them.
test('the feature column stays over the scrolled columns', async ({ page }) => {
	await page.setViewportSize({ width: 320, height: 900 });
	await page.goto(`conformance/${sources[0].matrix}/`);
	const tile = page.locator('table.matrix tbody .tile').first();
	await tile.scrollIntoViewIfNeeded();
	const seen = await tile.evaluate((el) => {
		const box = el.closest('.scroll')!;
		const left = () => el.getBoundingClientRect().left - box.getBoundingClientRect().left;
		box.scrollLeft += left() - 20;
		const r = el.getBoundingClientRect();
		const top = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
		return {
			tile: Math.round(left()),
			header: Math.round(
				box.querySelector('thead .pin')!.getBoundingClientRect().left - box.getBoundingClientRect().left
			),
			nameOnTop: el.closest('tr')!.querySelector('th')!.contains(top)
		};
	});
	expect(seen).toEqual({ tile: 20, header: 0, nameOnTop: true });
});

// The features' names don't scroll, so the scrollbar isn't under them.
test('the scrollbar is under the scrolled columns only, and moves with them', async ({ page }) => {
	await page.setViewportSize({ width: 320, height: 900 });
	await page.goto(`conformance/${sources[0].matrix}/`);
	const bar = page.getByTestId('scrollbar-x');
	await bar.scrollIntoViewIfNeeded();
	const box = page.locator('.scroll', { has: page.locator('table.matrix') });
	const at = (await bar.boundingBox())!;
	const names = (await page.locator('thead .pin').boundingBox())!;
	const table = (await box.boundingBox())!;
	expect(Math.abs(at.x - (names.x + names.width))).toBeLessThanOrEqual(1);
	expect(Math.abs(at.x + at.width - (table.x + table.width))).toBeLessThanOrEqual(1);

	// Held by its edge, the thumb goes as far as the pointer does, also off the bar, and stops at its end.
	const moved = async () => Math.round((await bar.locator('.thumb').boundingBox())!.x - at.x);
	const y = at.y + at.height / 2;
	await page.mouse.move(at.x + 2, y);
	await page.mouse.down();
	expect(await moved()).toBe(0);
	await page.mouse.move(at.x + 22, y);
	await expect.poll(moved).toBe(20);
	await page.mouse.move(at.x + at.width, y - 100);
	await page.mouse.up();
	const unseen = () => box.evaluate((el) => el.scrollWidth - el.clientWidth - el.scrollLeft);
	await expect.poll(unseen).toBeLessThanOrEqual(1);

	await box.evaluate((el) => (el.scrollLeft = 0));
	await expect.poll(moved).toBe(0);
	// Let go, it no longer follows the pointer.
	await page.mouse.move(at.x + 22, y);
	expect(await moved()).toBe(0);
});
