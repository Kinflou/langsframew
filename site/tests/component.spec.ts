import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';

const read = <T>(path: string) =>
	JSON.parse(readFileSync(new URL(`../build/data/${path}`, import.meta.url), 'utf8')) as T;
interface Claim {
	proven_by: string[] | null;
	failing: string[] | null;
	absent: string[] | null;
}
const manifest = read<{
	sources: { id: string; kind: string; index: string; status: string }[];
	components: { id: string; sources: string[] }[];
}>('manifest.json');

// A claim's cell counts its tests and names only those that didn't pass; the count opens that column's tests.
for (const [what, wanted] of [
	['that all passed', (c: Claim) => !c.failing?.length && !c.absent?.length],
	['of which one failed', (c: Claim) => !!c.failing?.length]
] as const)
	test(`a claim's tests, ${what}, open from their count`, async ({ page }) => {
		const found = manifest.components.flatMap((component) =>
			manifest.sources
				.filter((s) => s.kind === 'conformance' && s.status === 'ok' && component.sources.includes(s.id))
				.flatMap((s) => {
					const { versions } = read<{ versions: { shard: string }[] }>(s.index);
					const { subjects } = read<{ subjects: Record<string, Record<string, Claim>> }>(
						versions.at(-1)!.shard
					);
					return Object.entries(subjects).flatMap(([subject, claims]) =>
						Object.entries(claims)
							.filter(([, c]) => c.proven_by?.length && wanted(c))
							.map(([feature, claim]) => ({
								component: component.id,
								source: s.id,
								subject,
								feature,
								claim
							}))
					);
				})
		)[0];
		test.skip(!found, 'no such claim');
		const { component, source, subject, feature, claim } = found;
		const bad = [...(claim.failing ?? []).map((t) => `✕ ${t}`), ...(claim.absent ?? []).map((t) => `∅ ${t}`)];
		const passed = claim.proven_by!.filter((t) => !claim.failing?.includes(t));
		const total = passed.length + bad.length;

		await page.goto(`component/${component}/`);
		const cell = page.locator('table.claims td').filter({
			has: page.locator(`a.state[href$="?${new URLSearchParams({ cell: `${source}.${subject}/${feature}` })}"]`)
		});
		const count = cell.getByRole('button');
		await expect(count).toHaveText(
			`${bad.length ? `${passed.length} of ` : ''}${total} ${total === 1 ? 'test' : 'tests'}`
		);
		await expect(cell.locator('code')).toHaveText(bad);

		await count.click();
		const list = page.getByRole('dialog');
		await expect(list.locator('li')).toHaveText([...passed, ...bad]);
		await expect(list).toBeInViewport({ ratio: 1 });
		await page.keyboard.press('Escape');
		await expect(list).toBeHidden();
	});
