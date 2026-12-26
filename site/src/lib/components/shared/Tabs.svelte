<script lang="ts" generics="T extends string">
	// A page's views, one of them shown.
	let { tabs, value, onpick }: { tabs: { id: T; label: string }[]; value: T; onpick: (id: T) => void } = $props();
</script>

<div class="row" role="tablist">
	{#each tabs as t (t.id)}
		<button role="tab" class={{ on: value === t.id }} aria-selected={value === t.id} onclick={() => onpick(t.id)}>
			{t.label}
		</button>
	{/each}
</div>
