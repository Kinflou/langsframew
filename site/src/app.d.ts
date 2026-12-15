declare global {
	namespace App {
		interface PageData {
			project: import('#lib/data.svelte.ts').Project;
			matrices: import('#lib/data.svelte.ts').MatrixInfo[];
		}
	}
}
export {};
