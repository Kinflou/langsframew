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
