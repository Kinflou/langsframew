<script lang="ts">
	// A matrix (/conformance/<matrix>/), or with `source` one implementation on it (/implementation/<source>/): that
	// source's columns only, one per target. At one version, or compared between two, or at several.
	import { SvelteSet } from 'svelte/reactivity';
	import { page } from '$app/state';
	import { FLAGS, FLAG_NAMES, VERDICTS, openMatrix } from '#lib/conformance.ts';
	import { under } from '#lib/links.ts';
	import { Loading } from '#lib/loading.svelte.ts';
	import { firstList, firstPair } from '#lib/pick.ts';
	import { UrlState } from '#lib/url.svelte.ts';
	import LoadState from '#lib/components/shared/LoadState.svelte';
	import PageTitle from '#lib/components/shared/PageTitle.svelte';
	import Tabs from '#lib/components/shared/Tabs.svelte';
	import Flags from './Flags.svelte';
	import MatrixCompare from './MatrixCompare.svelte';
	import MatrixVersions from './MatrixVersions.svelte';
	import MatrixView from './MatrixView.svelte';
	import Missing from './Missing.svelte';
	import Tile from './Tile.svelte';

	let { matrix, source }: { matrix: string; source?: string } = $props();
	const url = new UrlState(['at', 'a', 'b', 'v', 'cell']);
	const loading = new Loading(() => openMatrix(matrix, source));
	let m = $derived(loading.value);

	let info = $derived(page.data.matrices.find((x) => x.id === matrix));
	let project = $derived(page.data.projects.find((p) => p.id === info?.project));
	let heading = $derived(
		source ? (m?.srcs[0]?.index.title ?? m?.unpublished[0]?.title ?? source) : `Conformance: ${matrix}`
	);
	// Here, so that another tab doesn't unfold them.
	const folded = new SvelteSet<string>();

	type Mode = 'matrix' | 'compare' | 'multi';
	const TABS: { id: Mode; label: string }[] = [
		{ id: 'matrix', label: 'Matrix' },
		{ id: 'compare', label: 'Compare A / B' },
		{ id: 'multi', label: 'N versions' }
	];
	let mode = $derived<Mode>(
		url.get('a') !== null || url.get('b') !== null ? 'compare' : url.get('v') !== null ? 'multi' : 'matrix'
	);
	function setMode(to: Mode) {
		const none = { a: null, b: null, v: null };
		const items = m?.items ?? [];
		const first = firstPair(items);
		if (to === 'matrix') url.set(none);
		else if (to === 'multi') url.set({ ...none, v: firstList(items) });
		else url.set({ ...none, a: url.get('a') ?? first.a, b: url.get('b') ?? first.b });
	}
</script>

<PageTitle
	title={heading}
	tab="{source ? heading : matrix} conformance"
	crumbs={source
		? [
				{ label: 'Implementations', href: under('/implementation/') },
				{ label: matrix, href: under(`/conformance/${matrix}/`) }
			]
		: project
			? [{ label: project.title }]
			: []}
/>
<p class="secondary">
	{#if source}
		This implementation alone, a column per target it was measured on. <a href={under(`/conformance/${matrix}/`)}>
			Compare it with the others
		</a>.
	{:else}
		{info?.description ?? ''}
	{/if}
	Each cell is a verdict: what the implementation claims, checked against the evidence its own run reached.
</p>
{#if m}<Missing unpublished={m.unpublished} failed={m.failed} srcs={m.srcs} />{/if}

<Tabs tabs={TABS} value={mode} onpick={setMode} />

<p class="legend muted">
	{#each VERDICTS as v (v)}<span class="state"><Tile {v} small />{v}</span>{/each}
	<span class="state"><Tile v={null} small />not listed</span>
	{#each FLAG_NAMES as fl (fl)}<span class="state" title={FLAGS[fl].text}><Flags flags={[fl]} />{fl}</span>{/each}
</p>

{#if !m}
	<LoadState of={loading} />
{:else if !m.srcs.length}
	{#if !m.failed.length}<p class="muted">No source on this matrix is published yet.</p>{/if}
{:else if mode === 'matrix'}
	<MatrixView {matrix} {m} alone={source !== undefined} {folded} {url} />
{:else if mode === 'compare'}
	<MatrixCompare {m} {url} />
{:else}
	<MatrixVersions {m} {url} />
{/if}

<style>
	.legend {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 14px;
		font-size: 12px;
	}
</style>
