<script lang="ts">
	// One card per component: its type, title, description and the kinds it has rows of.
	import { KINDS, under, type ComponentInfo, type ManifestSource } from './data.svelte';

	let { components, sources }: { components: ComponentInfo[]; sources: ManifestSource[] } = $props();

	function kinds(c: ComponentInfo) {
		const have = new Set(c.sources.map((id) => sources.find((s) => s.id === id)?.kind));
		return KINDS.filter((k) => have.has(k.kind)).map((k) => k.label);
	}
</script>

<div class="cards">
	{#each components as c (c.id)}
		<a class="card" href={under(`/component/${c.id}/`)} data-component={c.id}>
			<div class="kind muted">{c.type}</div>
			<div class="title">{c.title}</div>
			{#if c.description}<div class="secondary">{c.description}</div>{/if}
			<div class="muted small">{kinds(c).join(' · ') || 'nothing published yet'}</div>
		</a>
	{/each}
</div>

<style>
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
		gap: 12px;
		margin-top: 8px;
	}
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
	.small {
		font-size: 12px;
		margin-top: auto;
	}
</style>
