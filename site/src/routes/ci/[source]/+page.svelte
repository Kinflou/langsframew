<script lang="ts">
	import { page } from '$app/state';
	import CiPage from '#lib/components/source/CiPage.svelte';
	let id = $derived(page.params.source ?? '');
</script>

{#key id}
	<CiPage {id} />
{/key}
