import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';

const manifest = JSON.parse(readFileSync(new URL('../build/data/manifest.json', import.meta.url), 'utf8')) as {
	sources: { kind: string; matrix: string | null; status: string }[];
};
const matrices = [
	...new Set(manifest.sources.filter((s) => s.kind === 'conformance' && s.status === 'ok').map((s) => s.matrix!))
];

// A matrix says how much of a column is proven twice, in its chart and in the table's header.
// Both leave out what's `n/a` for the column, which the synthetic dataset has: a role's column (#74).
for (const m of matrices) {
	test(`conformance ${m}: a column's chart and header count the same features`, async ({ page }) => {
		await page.goto(`conformance/${m}/`);
		const heads = page.locator('thead .rollup');
		await expect(heads.first()).toBeVisible();
		const counts = (await heads.allInnerTexts()).map((t) => t.trim());
		await expect(page.locator('figure figcaption .muted')).toHaveText(
			counts.map((n) => new RegExp(`^${n} proven at `))
		);
	});
}
