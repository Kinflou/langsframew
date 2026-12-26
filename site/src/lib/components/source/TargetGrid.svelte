<script lang="ts">
	// One version's numbers per target: a column for each (DATA.md "Targets").
	import { Locations, type LocatedKind } from '#lib/locations.svelte.ts';
	import VirtualTable from '#lib/components/shared/VirtualTable.svelte';
	import FileLink from '#lib/components/shared/FileLink.svelte';
	import type { Source } from '#lib/source.svelte.ts';
	import { fmtUnit } from '#lib/format.ts';
	import { inGroup } from '#lib/pick.ts';

	let {
		src,
		vi,
		metric,
		group = '',
		text = ''
	}: { src: Source<LocatedKind>; vi: number; metric: string; group?: string; text?: string } = $props();

	interface Row {
		key: string;
		/** The metric's place in the index, by target. */
		at: Map<string, number>;
		/** The place of its number without a target, if it has one. */
		plain?: number;
	}
	/** The metric's rows at this version: one per key, with the targets it has a number for. */
	let rows = $derived.by(() => {
		void src.rev;
		const t = text.toLowerCase();
		const by = new Map<string, Row>();
		src.index.metrics.forEach((m, i) => {
			if (!m.target || m.metric !== `${metric}@${m.target}` || typeof src.columns[i][vi] !== 'number') return;
			if (!inGroup(m.group, group) || (t && !m.key.toLowerCase().includes(t))) return;
			if (!by.has(m.key)) by.set(m.key, { key: m.key, at: new Map() });
			by.get(m.key)!.at.set(m.target, i);
		});
		src.index.metrics.forEach((m, i) => {
			const row = !m.target && m.metric === metric ? by.get(m.key) : undefined;
			if (row && typeof src.columns[i][vi] === 'number') row.plain = i;
		});
		return [...by.values()];
	});
	let targets = $derived([...new Set(rows.flatMap((r) => [...r.at.keys()]))].sort());
	let plain = $derived(rows.some((r) => r.plain !== undefined));
	const written = (i: number | undefined) =>
		i === undefined ? '–' : fmtUnit(src.columns[i][vi], src.index.metrics[i].unit);
	const locs = new Locations(
		() => src,
		() => vi
	);
</script>

<div data-testid="target-grid">
	<VirtualTable {rows} height={480} empty="Nothing per target at this version.">
		{#snippet header()}
			<tr>
				<th>{src.index.kind === 'size' ? 'artifact' : 'benchmark'}</th>
				{#if plain}<th class="num">no target</th>{/if}
				{#each targets as t (t)}<th class="num">{t}</th>{/each}
			</tr>
		{/snippet}
		{#snippet row(r: Row)}
			<tr>
				<td title={r.key}>{r.key} <FileLink loc={locs.of[r.key]} /></td>
				{#if plain}<td class="num">{written(r.plain)}</td>{/if}
				{#each targets as t (t)}<td class="num">{written(r.at.get(t))}</td>{/each}
			</tr>
		{/snippet}
	</VirtualTable>
</div>
