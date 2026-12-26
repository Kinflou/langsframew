<script lang="ts">
	import { page } from '$app/state';
	import SourcePage from '#lib/components/source/SourcePage.svelte';
	import FuzzChart from '#lib/components/source/FuzzChart.svelte';
	import Shard from '#lib/components/source/Shard.svelte';
	import VirtualTable from '#lib/components/shared/VirtualTable.svelte';
	import { fmtNum } from '#lib/data.svelte.ts';

	interface Target {
		seconds?: number | null;
		executions?: number | null;
		corpus?: number | null;
		findings?: number | null;
		error?: string;
	}
	interface FuzzShard {
		targets?: Record<string, Target>;
		proptest?: { cases?: number; properties?: Record<string, string>; error?: string } | null;
	}
	let id = $derived(page.params.source ?? '');
</script>

{#key id}
	<SourcePage {id} heading="Fuzzing">
		{#snippet chart(src, ctx)}
			<FuzzChart {src} {ctx} />
		{/snippet}
		{#snippet detail(src, vi)}
			<Shard {src} {vi}>
				{#snippet children(s: FuzzShard)}
					<VirtualTable rows={Object.entries(s.targets ?? {})} height={300}>
						{#snippet header()}
							<tr>
								<th>target</th><th class="num">executions</th><th class="num">corpus</th><th
									class="num"
								>
									findings
								</th><th class="num"> seconds </th><th>error</th>
							</tr>
						{/snippet}
						{#snippet row([name, t]: [string, Target])}
							<tr>
								<td>{name}</td>
								<td class="num">{fmtNum(t.executions)}</td>
								<td class="num">{fmtNum(t.corpus)}</td>
								<td class="num">{fmtNum(t.findings)}</td>
								<td class="num">{fmtNum(t.seconds)}</td>
								<td class="error">{t.error ?? ''}</td>
							</tr>
						{/snippet}
					</VirtualTable>
					{#if s.proptest}
						<h2>Property tests ({fmtNum(s.proptest.cases ?? null)} cases)</h2>
						{#if s.proptest.error}<p class="error">{s.proptest.error}</p>{/if}
						<ul class="props">
							{#each Object.entries(s.proptest.properties ?? {}) as [p, v] (p)}
								<li class="state"><span class="swatch s-{v}"></span>{p}: {v}</li>
							{/each}
						</ul>
					{:else}
						<p class="muted">No property-test run in this version.</p>
					{/if}
				{/snippet}
			</Shard>
		{/snippet}
	</SourcePage>
{/key}

<style>
	.props {
		list-style: none;
		padding: 0;
		columns: 2 260px;
	}
	.props li {
		display: flex;
	}
</style>
