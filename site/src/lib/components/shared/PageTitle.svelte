<script lang="ts">
	// A page's name, as its heading and in the browser's tab, below the pages it is under.
	import { page } from '$app/state';

	let {
		title,
		tab = title,
		crumbs = []
	}: {
		title: string;
		/** The tab's text, when it says more than the heading. */
		tab?: string;
		crumbs?: { label: string; href?: string }[];
	} = $props();
</script>

<svelte:head><title>{tab} · {page.data.site.title}</title></svelte:head>

{#if crumbs.length}
	<p class="muted crumbs">
		{#each crumbs as c, i (i)}{#if i}{' / '}{/if}{#if c.href}<a href={c.href}>
					{c.label}
				</a>{:else}{c.label}{/if}{/each}
	</p>
{/if}
<h1>{title}</h1>

<style>
	.crumbs {
		margin: 0 0 4px;
		font-size: 13px;
	}
</style>
