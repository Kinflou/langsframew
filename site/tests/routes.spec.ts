import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';

const manifest = JSON.parse(readFileSync(new URL('../build/data/manifest.json', import.meta.url), 'utf8')) as {
	sources: { id: string; kind: string; title: string; status: string }[];
};
/** The header's entry of each kind. */
const ENTRIES: Record<string, string> = {
	bench: 'Performance',
	size: 'Performance',
	compile: 'Performance',
	conformance: 'Testing',
	fuzz: 'Testing',
	coverage: 'Testing',
	ci: 'CI'
};

for (const [kind, entry] of Object.entries(ENTRIES)) {
	test(`${kind}: its index and its sources' pages are in the header's ${entry}`, async ({ page }) => {
		const src = manifest.sources.find((s) => s.kind === kind && s.status === 'ok');
		test.skip(!src, 'no such source');
		// A kind that's alone in its entry is the entry itself.
		const active = page.locator('header .entry.active');
		await page.goto(`${kind}/`);
		await expect(active).toContainText(entry);
		const label = await page.getByRole('heading', { level: 1 }).innerText();
		await expect(page).toHaveTitle(new RegExp(`^${label} · `));

		await page.goto(`${kind === 'conformance' ? 'implementation' : kind}/${src!.id}/`);
		await expect(active).toContainText(entry);
		await expect(page.getByRole('heading', { level: 1 })).toContainText(src!.title);
	});
}

for (const path of ['nope/', 'nope/nope/', 'ratio/nope/', 'ratio/nope/nope/'])
	test(`${path}, of no kind there is, isn't found`, async ({ page }) => {
		await page.goto(path);
		await expect(page.getByRole('heading', { level: 1 })).toHaveText('404');
	});

// One route has every kind's index, so going from one to another keeps the page and changes its kind.
test("from one kind's index to another's, the list is the other's", async ({ page }) => {
	const [from, to] = ['size', 'bench'].map((k) => manifest.sources.filter((s) => s.kind === k));
	test.skip(!from.length || !to.length, 'no size or no benchmark source');
	const cards = page.locator('main a[href*="/size/"], main a[href*="/bench/"]');
	await page.goto('size/');
	await expect(cards).toHaveCount(from.length);
	await page.getByRole('button', { name: 'Performance' }).click();
	await page.locator('.menu a.heading[href$="/bench/"]').first().click();
	await expect(page).toHaveURL(/\/bench\/$/);
	await expect(cards).toHaveCount(to.length);
	for (const s of to) await expect(page.locator(`main a[href$="/bench/${s.id}/"]`)).toBeVisible();
});
