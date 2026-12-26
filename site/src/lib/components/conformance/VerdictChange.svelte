<script lang="ts">
	// How a verdict changed; only what it became when there was none before.
	import type { Value } from '#lib/dataset.ts';
	import Verdict from './Verdict.svelte';

	let { from, to }: { from: Value | undefined; to: Value } = $props();
</script>

{#if from !== undefined}<span class="state"><Verdict v={from} /></span> →{/if}
<span class="state"><Verdict v={to} /></span>
