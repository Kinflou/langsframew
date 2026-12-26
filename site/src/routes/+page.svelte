<script lang="ts">
	import { page } from '$app/state';
	import { onMount } from 'svelte';
	import ComponentCards from '#lib/components/component/ComponentCards.svelte';
	import RatioCards from '#lib/components/ratio/RatioCards.svelte';
	import SourceCards from '#lib/components/source/SourceCards.svelte';
	import type { Comparison, ComponentInfo, ManifestSource } from '#lib/dataset.ts';
	import { isRatioKind, KINDS, RATIOS } from '#lib/kinds.ts';
	import { under } from '#lib/links.ts';
	import { errText, loadManifest } from '#lib/load.ts';

	let sources = $state<ManifestSource[]>([]);
	let components = $state<ComponentInfo[]>([]);
	let ratios = $state<Comparison[]>([]);
	let err = $state('');
	onMount(() => {
		loadManifest().then(
			(m) => ((sources = m.sources), (components = m.components), (ratios = m.comparisons)),
			(e) => (err = errText(e))
		);
	});
	let groups = $derived(
		KINDS.map((k) => ({
			...k,
			list: sources.filter((s) => s.kind === k.kind),
			// Its comparisons, and their own area.
			ratios: ratios.filter((c) => c.kind === k.kind),
			area: isRatioKind(k.kind) ? RATIOS[k.kind] : null
		})).filter((g) => g.list.length)
	);
</script>

<svelte:head><title>{page.data.site.title}</title></svelte:head>

<h1>{page.data.site.title}</h1>
<p class="secondary">
	Benchmarks, fuzzing, conformance, size, coverage, compile times and CI over every published version.
</p>
{#if err}<p class="error">{err}</p>{/if}

{#if components.length}
	<h2 class="kind-h"><a href={under('/component/')}>Components</a></h2>
	<ComponentCards {components} {sources} />
{/if}

{#each groups as g (g.kind)}
	{const beside = $derived(g.area !== null && g.ratios.length > 0)}
	<div class={{ beside }}>
		<section>
			<h2 class="kind-h"><a href={under(`/${g.kind}/`)}>{g.label}</a></h2>
			<SourceCards sources={g.list} />
		</section>
		{#if g.area && beside}
			<section>
				<h2 class="kind-h"><a href={under(g.area.path)}>{g.area.label}</a></h2>
				<RatioCards comparisons={g.ratios} />
			</section>
		{/if}
	</div>
{/each}

<style>
	.kind-h {
		margin-top: 24px;
	}
	.kind-h a {
		color: inherit;
		text-decoration: none;
	}
	.kind-h a:hover {
		text-decoration: underline;
	}
	/* A kind's sources and their ratios, side by side with a line between; stacked when narrow. */
	@media (min-width: 860px) {
		.beside {
			display: grid;
			grid-template-columns: 1fr 1fr;
			column-gap: 25px;
			margin-top: 24px;
		}
		.beside .kind-h {
			margin-top: 0;
		}
		.beside > section + section {
			border-left: 1px solid var(--border);
			margin-left: -13px;
			padding-left: 12px;
		}
	}
</style>
