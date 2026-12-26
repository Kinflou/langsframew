declare global {
	namespace App {
		interface PageData {
			site: import('#lib/dataset.ts').Site;
			projects: import('#lib/dataset.ts').ProjectInfo[];
			matrices: import('#lib/dataset.ts').MatrixInfo[];
		}
	}
}
export {};
