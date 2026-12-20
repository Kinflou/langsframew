<script lang="ts">
	// A key or a test id, linked to its file when its shard says where it is (DATA.md "Locations").
	import type { Location } from './data.svelte';

	let { text, loc, cls = '' }: { text: string; loc?: Location | null; cls?: string } = $props();
	let title = $derived.by(() => {
		if (!loc) return undefined;
		const span = loc.span ? (loc.span[0] === loc.span[1] ? `:${loc.span[0]}` : `:${loc.span[0]}–${loc.span[1]}`) : '';
		return `${loc.path}${span} at ${loc.commit.slice(0, 8)}${loc.pinned ? '' : ', the default branch: not necessarily what ran'}`;
	});
</script>

{#if loc}<a class="loc" class:unpinned={!loc.pinned} href={loc.url} {title}><code class={cls}>{text}</code></a>{:else}<code class={cls}>{text}</code>{/if}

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
</style>
