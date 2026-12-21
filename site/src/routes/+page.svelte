<script lang="ts">
	import { page } from '$app/state';
	import { onMount } from 'svelte';
	import ComponentCards from '#lib/ComponentCards.svelte';
	import SourceCards from '#lib/SourceCards.svelte';
	import { KINDS, loadManifest, type ComponentInfo, type ManifestSource, under } from '#lib/data.svelte.ts';

	let sources = $state<ManifestSource[]>([]);
	let components = $state<ComponentInfo[]>([]);
	let err = $state('');
	onMount(() => {
		loadManifest().then(
			(m) => ((sources = m.sources), (components = m.components)),
			(e) => (err = String(e))
		);
	});
	let groups = $derived(KINDS.map((k) => ({ ...k, list: sources.filter((s) => s.kind === k.kind) })).filter((g) => g.list.length));
	let twoBenches = $derived(sources.filter((s) => s.kind === 'bench' && s.status === 'ok').length >= 2);
</script>

<svelte:head><title>{page.data.project.title}</title></svelte:head>

<h1>{page.data.project.title}</h1>
<p class="secondary">Benchmarks, fuzzing, conformance, size, coverage, compile times and CI over every published version.</p>
{#if err}<p class="error">{err}</p>{/if}

{#if components.length}
	<h2 class="kind-h"><a href={under('/component/')}>Components</a></h2>
	<ComponentCards {components} {sources} />
{/if}

{#each groups as g (g.kind)}
	<h2 class="kind-h"><a href={under(`/${g.kind}/`)}>{g.label}</a></h2>
	<SourceCards sources={g.list} ratio={g.kind === 'bench' && twoBenches} />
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
</style>
