<script lang="ts" generics="K extends keyof typeof TABLES">
	// Size, compile and coverage: the bench page's machinery, with the unit and
	// regression direction taken from each metric (DATA.md).
	import SourcePage from './SourcePage.svelte';
	import BenchChart from './BenchChart.svelte';
	import Shard from './Shard.svelte';
	import VirtualTable from '#lib/components/shared/VirtualTable.svelte';
	import FileLink from '#lib/components/shared/FileLink.svelte';
	import { TABLES } from '#lib/tables.ts';

	let { id, kind }: { id: string; kind: K } = $props();
</script>

<SourcePage {id} {kind}>
	{#snippet chart(src, ctx)}
		<BenchChart {src} {ctx} />
	{/snippet}
	{#snippet detail(src, vi)}
		<Shard {src} {vi}>
			{#snippet children(s)}
				{const t = $derived(TABLES[kind](s))}
				{#if t.note}<p class="muted">{t.note}</p>{/if}
				<VirtualTable rows={t.rows} height={360}>
					{#snippet header()}
						<tr>
							{#each t.cols as c, k (c)}<th class={{ num: k > 0 }}>{c}</th>{/each}
						</tr>
					{/snippet}
					{#snippet row(r: string[])}
						<tr>
							{#each r as c, k (k)}
								<td class={{ num: k > 0 }} title={k === 0 ? c : undefined}>
									{c}{#if k === 0}{' '}<FileLink loc={s.locations[c]} />{/if}
								</td>
							{/each}
						</tr>
					{/snippet}
				</VirtualTable>
			{/snippet}
		</Shard>
	{/snippet}
</SourcePage>
