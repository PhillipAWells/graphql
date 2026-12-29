import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';

/** A temporary directory with a workspace and a sibling directory outside it. */
export function createWorkspace() {
	const base = mkdtempSync(join(tmpdir(), 'nx-graphql-'));
	const root = join(base, 'workspace');
	const outside = join(base, 'outside');
	mkdirSync(root);
	mkdirSync(outside);
	return {
		root,
		outside,
		write(path: string, content: string): void {
			mkdirSync(dirname(join(root, path)), { recursive: true });
			writeFileSync(join(root, path), content);
		},
		remove: () => rmSync(base, { recursive: true, force: true }),
	};
}
