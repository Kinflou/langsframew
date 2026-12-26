<script lang="ts">
	import SourcePage from '#lib/components/source/SourcePage.svelte';
	import BenchChart from '#lib/components/source/BenchChart.svelte';
	import Shard from '#lib/components/source/Shard.svelte';
	import VirtualTable from '#lib/components/shared/VirtualTable.svelte';
	import type { BenchShard } from '#lib/dataset.ts';
	import { fmtNum } from '#lib/format.ts';
	import type { PageProps } from './$types';

	let { params }: PageProps = $props();
	function flat(s: BenchShard) {
		return Object.entries(s.benches).flatMap(([k, ms]) => Object.entries(ms).map(([m, v]) => ({ k, m, v })));
	}
</script>

{#key params.source}
	<SourcePage id={params.source} kind="bench">
		{#snippet chart(src, ctx)}
			<BenchChart {src} {ctx} />
		{/snippet}
		{#snippet detail(src, vi)}
			<Shard {src} {vi}>
				{#snippet children(s: BenchShard)}
					<VirtualTable rows={flat(s)} height={360}>
						{#snippet header()}<tr>
								<th>benchmark</th><th>metric</th><th class="num">value</th>
							</tr>{/snippet}
						{#snippet row(r: { k: string; m: string; v: number | null })}
							<tr><td title={r.k}>{r.k}</td><td>{r.m}</td><td class="num">{fmtNum(r.v)}</td></tr>
						{/snippet}
					</VirtualTable>
				{/snippet}
			</Shard>
		{/snippet}
	</SourcePage>
{/key}
