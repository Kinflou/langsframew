<script lang="ts">
	// A card that links to a page: what it is, its title, then its content. In a `.cards` grid.
	import type { Snippet } from 'svelte';
	import type { HTMLAnchorAttributes } from 'svelte/elements';
	import { under } from '#lib/data.svelte.ts';

	let {
		href,
		kind,
		title,
		sub,
		tall = false,
		children,
		...rest
	}: {
		href: string;
		kind: string;
		title: string;
		/** After the title, quieter. */ sub?: string;
		/** Its height is kept while its content loads. */ tall?: boolean;
		children: Snippet;
	} & HTMLAnchorAttributes = $props();
</script>

<a class={['card', { tall }]} href={under(href)} {...rest}>
	<div class="kind muted">{kind}</div>
	<div class="title">
		{title}{#if sub}{' '}<span class="sub muted">{sub}</span>{/if}
	</div>
	{@render children()}
</a>

<style>
	.card {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 12px 14px;
		background: var(--surface-1);
		border: 1px solid var(--border);
		border-radius: 8px;
		color: inherit;
		text-decoration: none;
	}
	.card.tall {
		min-height: 174px;
	}
	.card:hover {
		border-color: var(--text-muted);
	}
	.kind {
		font-size: 12px;
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}
	.title {
		font-weight: 600;
		font-size: 16px;
	}
	.sub {
		font-weight: 400;
		font-size: 13px;
	}
	/* At the card's foot, however tall its row. */
	.card > :global(.foot) {
		margin-top: auto;
	}
</style>
