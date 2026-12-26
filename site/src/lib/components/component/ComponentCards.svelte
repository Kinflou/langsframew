<script lang="ts">
	// One card per component: its type, title, description and the kinds it has rows of.
	import Card from '#lib/components/shared/Card.svelte';
	import type { ComponentInfo, ManifestSource } from '#lib/dataset.ts';
	import { KINDS } from '#lib/kinds.ts';

	let { components, sources }: { components: ComponentInfo[]; sources: ManifestSource[] } = $props();

	function kinds(c: ComponentInfo) {
		const have = new Set(c.sources.map((id) => sources.find((s) => s.id === id)?.kind));
		return KINDS.filter((k) => have.has(k.kind)).map((k) => k.label);
	}
</script>

<div class="cards">
	{#each components as c (c.id)}
		<Card href="/component/{c.id}/" kind={c.type} title={c.title} data-component={c.id}>
			{#if c.description}<div class="secondary">{c.description}</div>{/if}
			<div class="muted small foot">{kinds(c).join(' · ') || 'nothing published yet'}</div>
		</Card>
	{/each}
</div>
