<script lang="ts">
	import { page } from '$app/state';
	import RatioPage from '#lib/RatioPage.svelte';
	let id = $derived(page.params.id ?? '');
</script>

{#key id}
	<RatioPage {id} kind="bench" />
{/key}
