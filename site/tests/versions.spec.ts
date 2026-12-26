import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';

interface Index {
	versions: { label: string; release: string | null }[];
	cycles: { id: string }[];
	metrics: { key: string; type: string; group: string | null }[];
}
const read = <T>(path: string) =>
	JSON.parse(readFileSync(new URL(`../build/data/${path}`, import.meta.url), 'utf8')) as T;
const sources = read<{ sources: { id: string; kind: string; status: string; index: string; matrix: string | null }[] }>(
	'manifest.json'
)
	.sources.filter((s) => s.status === 'ok')
	.map((s) => ({ ...s, ...read<Index>(s.index) }));
const fuzz = sources.find((s) => s.kind === 'fuzz' && s.cycles.length > 1);
const conformance = sources.find((s) => s.kind === 'conformance' && s.versions.length > 2);

for (const [name, src, path, key] of [
	['a source page', sources.find((s) => s.kind === 'bench' && s.versions.length > 2), 'bench', (l: string) => l],
	['a matrix', conformance, 'implementation', (l: string) => `${conformance?.id}:${l}`]
] as const) {
	test(`${name}'s N versions can each be removed, and others added in order`, async ({ page }) => {
		test.skip(!src, 'no source with three versions');
		const [first, second, third] = src!.versions.map((v) => key(v.label));
		await page.goto(`${path}/${src!.id}/?v=${first},${third}`);
		const removes = page.getByRole('button', { name: /^remove / });
		await expect(removes).toHaveCount(2);
		await page.locator('[data-picker=add]').click();
		await page.getByLabel('show dev versions').check();
		await page.getByRole('option', { name: src!.versions[1].label, exact: false }).last().click();
		await expect(page).toHaveURL(new RegExp(`\\?v=${second && [first, second, third].join(',')}$`));
		await removes.nth(1).click();
		await expect(page).toHaveURL(new RegExp(`\\?v=${first},${third}$`));
		await removes.first().click();
		await removes.first().click();
		await expect(page).toHaveURL(new RegExp(`/${path}/${src!.id}/$`));
		await expect(removes).toHaveCount(0);
	});
}

test("the fuzz page's group menu filters its targets and its property tests", async ({ page }) => {
	test.skip(!fuzz, 'no fuzz source with two cycles');
	const targets = [
		...new Set(fuzz!.metrics.filter((m) => m.type === 'number' && m.key !== 'proptest').map((m) => m.key))
	];
	const only = targets[0];
	// The example's targets are in no group.
	await page.route(`**/${fuzz!.index}`, (route) => {
		const index = read<Index>(fuzz!.index);
		for (const m of index.metrics) if (m.key === only) m.group = 'wire/decode';
		return route.fulfill({ json: index });
	});
	await page.goto(`fuzz/${fuzz!.id}/`);
	const boxes = page.locator('.targets input');
	await expect(boxes).toHaveCount(targets.length);
	await page.getByLabel('group').selectOption('wire/decode');
	await expect(boxes).toHaveCount(1);
	await expect(page.locator('.targets label')).toContainText(only);
	await expect(page.locator('.strip')).toHaveCount(0);
});

test("the fuzz chart's range is in its address", async ({ page }) => {
	test.skip(!fuzz, 'no fuzz source with two cycles');
	await page.goto(`fuzz/${fuzz!.id}/`);
	const range = page.getByLabel('range');
	const start = await range.inputValue();
	await range.selectOption('all');
	const { versions } = fuzz!;
	await expect(page).toHaveURL(new RegExp(`\\?x=${versions[0].label}\\.\\.${versions.at(-1)!.label}$`));
	await page.reload();
	await expect(range).toHaveValue('all');
	await page.goBack();
	await expect(range).toHaveValue(start);
});
