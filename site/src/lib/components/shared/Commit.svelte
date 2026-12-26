<script lang="ts">
	// A commit's short hash, linked to it on GitHub.
	import { shortCommit } from '#lib/format.ts';
	import { commitHref } from '#lib/links.ts';

	let { repo, commit }: { repo: string; commit: string } = $props();
</script>

<a class="mono" href={commitHref(repo, commit)}>{shortCommit(commit)}</a>
