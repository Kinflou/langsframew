<script lang="ts">
	// N versions side by side: one column per chosen version.
	import { Locations, type LocatedKind } from '#lib/locations.svelte.ts';
	import VirtualTable from '#lib/components/shared/VirtualTable.svelte';
	import Verdict from '#lib/components/conformance/Verdict.svelte';
	import FileLink from '#lib/components/shared/FileLink.svelte';
	import type { Value } from '#lib/dataset.ts';
	import type { Source } from '#lib/source.svelte.ts';
	import { fmtUnit } from '#lib/format.ts';
	import { inGroup } from '#lib/pick.ts';

	let {
		src,
		vs,
		group = '',
		text = ''
	}: { src: Source<LocatedKind>; vs: number[]; group?: string; text?: string } = $props();

	interface Row {
		key: string;
		name: string;
		unit: string | null;
		vals: (Value | undefined)[];
	}
	let rows = $derived.by(() => {
		void src.rev;
		const t = text.toLowerCase();
		const out: Row[] = [];
		src.index.metrics.forEach((m, i) => {
			if (!inGroup(m.group, group)) return;
			const name = src.nameOf(m);
			if (t && !name.toLowerCase().includes(t)) return;
			out.push({ key: m.key, name, unit: m.unit, vals: vs.map((v) => src.columns[i][v]) });
		});
		return out;
	});
	// Each key's file at the newest chosen version (DATA.md "Locations").
	const locs = new Locations(
		() => src,
		() => (vs.length ? Math.max(...vs) : null)
	);
</script>

<VirtualTable {rows} height={480}>
	{#snippet header()}
		<tr>
			<th>metric</th>
			{#each vs as v (v)}<th class="num">{src.index.versions[v].label}</th>{/each}
		</tr>
	{/snippet}
	{#snippet row(r: Row)}
		<tr>
			<td title={r.name}>{r.name} <FileLink loc={locs.of[r.key]} /></td>
			{#each r.vals as x, k (k)}
				<td class="num">
					{#if typeof x === 'string'}<span class="state"><Verdict v={x} /></span>{:else}{fmtUnit(
							x,
							r.unit
						)}{/if}
				</td>
			{/each}
		</tr>
	{/snippet}
</VirtualTable>
