import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';

const manifest = JSON.parse(readFileSync(new URL('../build/data/manifest.json', import.meta.url), 'utf8')) as {
	sources: { id: string; title: string; kind: string; matrix: string | null; status: string }[];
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
	expect(seen).toEqual({ tile: 20, header: 1, nameOnTop: true });
});
