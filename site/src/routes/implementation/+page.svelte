<script lang="ts">
	// /implementation/: every implementation as a card, by the matrix it is on, and what compares those with each other.
	import LoadState from '#lib/components/shared/LoadState.svelte';
	import PageTitle from '#lib/components/shared/PageTitle.svelte';
	import RatioCards from '#lib/components/ratio/RatioCards.svelte';
	import SourceCards from '#lib/components/source/SourceCards.svelte';
	import { RATIO_KINDS, RATIOS } from '#lib/kinds.ts';
	import { under } from '#lib/links.ts';
	import { loadManifest } from '#lib/load.ts';
	import { Loading } from '#lib/loading.svelte.ts';
	import { comparisonsOn } from '#lib/ratio.ts';

	const manifest = new Loading(loadManifest);
	let groups = $derived.by(() => {
		const m = manifest.value;
		if (!m) return [];
		return m.matrices
			.map(({ id, description }) => {
				const comparisons = comparisonsOn(m, id);
				return {
					id,
					description,
					list: m.sources.filter((s) => s.matrix === id),
					ratios: RATIO_KINDS.map((kind) => ({
						...RATIOS[kind],
						list: comparisons.filter((c) => c.kind === kind)
					})).filter((r) => r.list.length)
				};
			})
			.filter((g) => g.list.length);
	});
</script>

<PageTitle title="Implementations" crumbs={[{ label: 'Conformance', href: under('/conformance/') }]} />
<p class="secondary">What claims each matrix's features, and how those compare with each other.</p>
{#if manifest.value}
	{#each groups as g (g.id)}
		<section data-matrix={g.id}>
			<h2><a class="flink" href={under(`/conformance/${g.id}/`)}>{g.id}</a></h2>
			<p class="secondary">
				{g.description ?? ''}
				<a href={under(`/conformance/${g.id}/`)}>
					{g.list.length > 1 ? 'Compare them feature by feature' : 'See it feature by feature'}
				</a>.
			</p>
			<SourceCards sources={g.list} />
			{#each g.ratios as r (r.path)}
				<h3><a class="flink" href={under(r.path)}>{r.label}</a></h3>
				<RatioCards comparisons={r.list} />
			{/each}
		</section>
	{:else}
		<p class="muted">No implementations declared.</p>
	{/each}
{:else}
	<LoadState of={manifest} />
{/if}

<style>
	/* Below its matrix's heading, which it is otherwise as large as. */
	h3 {
		font-size: 14px;
		color: var(--text-secondary);
	}
</style>
