<script lang="ts">
	import ComponentPage from '#lib/components/component/ComponentPage.svelte';
	import type { PageProps } from './$types';

	let { params }: PageProps = $props();
</script>

{#key params.id}
	<ComponentPage id={params.id} />
{/key}
