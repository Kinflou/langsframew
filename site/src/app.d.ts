declare global {
	namespace App {
		interface PageData {
			site: import('#lib/data.svelte.ts').Site;
			projects: import('#lib/data.svelte.ts').ProjectInfo[];
			matrices: import('#lib/data.svelte.ts').MatrixInfo[];
		}
	}
}
export {};
