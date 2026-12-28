import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';

const manifest = JSON.parse(readFileSync(new URL('../build/data/manifest.json', import.meta.url), 'utf8')) as {
	generated: string;
	reports: { repo: string; url: string; commit: string }[];
};

for (const [after, text] of [
	[20_000, 'just now'],
	[52 * 60_000, '52 min ago'],
	[5.5 * 3_600_000, '5 h ago'],
	[3 * 86_400_000, '3 days ago']
] as const)
	test(`the header says the site was updated ${text}`, async ({ page }) => {
		await page.clock.setFixedTime(Date.parse(manifest.generated) + after);
		await page.goto('');
		await expect(page.getByRole('button', { name: 'Updated' })).toContainText(`Updated ${text}`);
	});

test('its menu says when, and lists the newest report of each repository', async ({ page }) => {
	await page.goto('');
	const updated = page.getByRole('button', { name: 'Updated' });
	await updated.focus();
	await page.keyboard.press('Enter');
	const menu = page.locator('.menu');
	await expect(menu).toContainText(`Built ${manifest.generated.slice(0, 10)}`);
	const rows = menu.locator('tbody tr');
	expect(manifest.reports.length).toBeGreaterThan(0);
	await expect(rows).toHaveCount(manifest.reports.length);
	for (const [i, r] of manifest.reports.entries()) {
		await expect(rows.nth(i)).toContainText(r.repo);
		await expect(rows.nth(i).locator('a.mono')).toHaveAttribute('href', `${r.url}/commit/${r.commit}`);
	}
	await page.keyboard.press('Escape');
	await expect(menu).toHaveCount(0);
});

/** The menu of a site whose repositories have long names. */
async function longNames(page: Page) {
	await page.route('**/data/manifest.json', (route) => {
		const reports = manifest.reports.map((r) => ({ ...r, repo: 'a-typescript-generator-with-a-long-name' }));
		return route.fulfill({ json: { ...manifest, reports } });
	});
	await page.goto('');
	await page.getByRole('button', { name: 'Updated' }).click();
	return page.locator('.menu');
}

test('on a wide screen a name stays on one line', async ({ page }) => {
	const name = (await longNames(page)).locator('tbody a').first();
	expect(await name.evaluate((a) => a.getClientRects().length)).toBe(1);
});

test('on a narrow screen the menu fits', async ({ page }) => {
	await page.setViewportSize({ width: 360, height: 740 });
	const menu = await longNames(page);
	const box = (await menu.boundingBox())!;
	expect(box.x).toBeGreaterThanOrEqual(0);
	expect(box.x + box.width).toBeLessThanOrEqual(360);
	expect(await menu.evaluate((m) => m.scrollWidth - m.clientWidth)).toBe(0);
});
