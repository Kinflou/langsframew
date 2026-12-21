<script lang="ts">
	import { page } from '$app/state';
	import ComponentPage from '#lib/ComponentPage.svelte';
	let id = $derived(page.params.id ?? '');
</script>

{#key id}
	<ComponentPage {id} />
{/key}
