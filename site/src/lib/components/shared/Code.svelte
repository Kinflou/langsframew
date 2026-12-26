<script lang="ts">
	// A key or a test id, linked to its file when its shard says where it is (DATA.md "Locations").
	import type { Location } from '#lib/dataset.ts';
	import { locTitle } from '#lib/format.ts';

	let { text, loc, cls = '' }: { text: string; loc?: Location | null; cls?: string } = $props();
</script>

{#if loc}<a class={['loc', { unpinned: !loc.pinned }]} href={loc.url} title={locTitle(loc)}>
		<code class={cls}>{text}</code>
	</a>{:else}<code class={cls}>
		{text}
	</code>{/if}

<style>
	.loc {
		text-decoration: none;
	}
	.loc code {
		color: var(--link);
	}
	.loc:hover code {
		text-decoration: underline;
	}
	.unpinned code {
		text-decoration: underline dotted;
	}
	code.failing {
		color: var(--critical);
	}
	code.absent {
		color: var(--text-muted);
	}
</style>
