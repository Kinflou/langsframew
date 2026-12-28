<script lang="ts">
	// How many of a claim's tests passed, as a button that opens the list of them, one per line.
	import Code from '#lib/components/shared/Code.svelte';
	import { testsOf, type Tested } from '#lib/conformance.ts';
	import type { Location } from '#lib/dataset.ts';

	let { claim, locs, title }: { claim: Tested; locs?: Record<string, Location>; title: string } = $props();
	const uid = $props.id();
	let items = $derived(testsOf(claim));
	let passed = $derived(items.filter((x) => !x.cls).length);
	/** The list is there only while it's open: a page has a count per claim. */
	let open = $state(false);
</script>

{#if items.length}
	<div>
		<button class="link small" popovertarget={uid} style:anchor-name="--{uid}">
			{passed < items.length ? `${passed} of ` : ''}{items.length}
			{items.length === 1 ? 'test' : 'tests'}
		</button>
		<div
			id={uid}
			class="pop"
			popover
			role="dialog"
			aria-label="Tests: {title}"
			style:position-anchor="--{uid}"
			onbeforetoggle={(e) => (open = e.newState === 'open')}
		>
			{#if open}
				<strong>{title}</strong>
				<ul class="small">
					{#each items as x (x.t)}<li><Code text={x.text} cls={x.cls} loc={locs?.[x.t]} /></li>{/each}
				</ul>
			{/if}
		</div>
	</div>
{/if}

<style>
	/* Centred in the window where a browser can't place it by its button. */
	.pop {
		max-width: min(560px, calc(100vw - 16px));
		/* Under half the window, so it fits above the button or below it. */
		max-height: 45vh;
		padding: 10px 14px;
		color: var(--text-primary);
		background: var(--surface-1);
		border: 1px solid var(--border);
		border-radius: 8px;
		box-shadow: 0 8px 24px rgb(0 0 0 / 0.3);
		overflow-wrap: anywhere;
	}
	@supports (position-area: bottom) {
		.pop {
			margin: 4px 0;
			position-area: bottom span-right;
			position-try-fallbacks:
				flip-block,
				flip-inline,
				flip-block flip-inline;
		}
	}
	ul {
		margin: 6px 0 0;
		padding: 0;
		list-style: none;
	}
</style>
