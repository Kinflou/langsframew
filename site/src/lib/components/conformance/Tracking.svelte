<script lang="ts">
	// Where a claim's gap is tracked, linked when it's a URL.
	let { text }: { text: string } = $props();
</script>

{#if /^https?:\/\//.test(text)}<a href={text}>{text}</a>{:else}{text}{/if}
