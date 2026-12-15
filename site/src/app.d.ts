declare global {
	namespace App {
		interface PageData {
			project: import('$lib/data.svelte').Project;
			matrices: import('$lib/data.svelte').MatrixInfo[];
		}
	}
}
export {};
