import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';

const manifest = JSON.parse(readFileSync(new URL('../build/data/manifest.json', import.meta.url), 'utf8')) as {
	sources: { matrix: string | null }[];
};
const matrix = manifest.sources.find((s) => s.matrix !== null)!.matrix!;

for (const width of [1280, 360])
	test(`the header stays in sight, and the version slider below it, ${width} px wide`, async ({ page }) => {
		await page.setViewportSize({ width, height: 740 });
		await page.goto(`conformance/${matrix}/`);
		const slider = page.locator('div.at');
		await expect(slider).toBeVisible();
		// Until the slider is stuck: scrolled to the table's middle.
		await page
			.locator('.matrix')
			.first()
			.evaluate((t) => {
				const { top, height } = t.getBoundingClientRect();
				window.scrollBy(0, top + height / 2);
			});
		const header = (await page.locator('header').boundingBox())!;
		expect(header.y).toBe(0);
		expect((await slider.boundingBox())!.y).toBeCloseTo(header.height, 0);
		await page.getByRole('button', { name: 'Testing' }).click();
		await page.locator('.menu a').first().click({ trial: true });
	});
