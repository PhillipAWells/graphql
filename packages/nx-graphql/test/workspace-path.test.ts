import { symlinkSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { checkWorkspaceGlob, resolveWorkspacePath } from '../src/workspace-path.js';
import { createWorkspace } from './workspace.js';

let workspace: ReturnType<typeof createWorkspace>;

beforeEach(() => {
	workspace = createWorkspace();
	workspace.write('src/a.graphql', '');
	// A junction needs no privilege on Windows; other systems ignore the type.
	symlinkSync(workspace.outside, join(workspace.root, 'escape'), 'junction');
	symlinkSync(join(workspace.outside, 'missing'), join(workspace.root, 'dangling'), 'junction');
});

afterEach(() => workspace.remove());

describe('resolveWorkspacePath', () => {
	it.each(['src/a.graphql', 'new/deep/file.ts', 'a..b/x', '..a/x', './src'])('accepts %s', (path) => {
		expect(resolveWorkspacePath(workspace.root, path)).toBe(join(workspace.root, path));
	});

	it.each([
		'',
		'/etc/passwd',
		'C:\\Windows',
		'C:file',
		'\\\\server\\share',
		'../x',
		'src/../../x',
		'src\\..\\x',
		'escape',
		'escape/new.ts',
		'escape/new/deep.ts',
		'dangling',
		'dangling/new.ts',
	])('rejects %j', (path) => {
		expect(() => resolveWorkspacePath(workspace.root, path)).toThrow(/Path/);
	});
});

describe('checkWorkspaceGlob', () => {
	it.each(['src/**/*.graphql', '**/*.{graphql,gql}', 'src/a.graphql', 'a..b/*.graphql'])('accepts %s', (pattern) => {
		expect(checkWorkspaceGlob(workspace.root, pattern)).toBe(pattern);
	});

	it.each([
		'/src/*.graphql',
		'../**/*.graphql',
		'{..,src}/*.graphql',
		'{/etc,src}/*.graphql',
		'!src/*.graphql',
		'https://example.com/graphql',
		'escape/**/*.graphql',
	])('rejects %s', (pattern) => {
		expect(() => checkWorkspaceGlob(workspace.root, pattern)).toThrow();
	});
});
