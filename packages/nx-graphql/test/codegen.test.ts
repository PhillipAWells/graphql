import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import executor, { type ICodegenOptions } from '../src/executors/codegen/executor.js';
import { createWorkspace } from './workspace.js';

let workspace: ReturnType<typeof createWorkspace>;
let errors: string[];

const OPTIONS: ICodegenOptions = {
	schemaFile: 'schema.graphql',
	documentsGlob: 'src/**/*.graphql',
	outputFile: 'src/generated/graphql.ts',
	preset: 'node',
};
const output = () => readFileSync(join(workspace.root, OPTIONS.outputFile), 'utf8');

beforeEach(() => {
	workspace = createWorkspace();
	workspace.write('schema.graphql', 'type Query { me: String! }\n');
	workspace.write('src/me.graphql', 'query currentUser { me }\n');
	errors = [];
	vi.spyOn(console, 'error').mockImplementation((message: string) => void errors.push(message));
});

afterEach(() => {
	vi.restoreAllMocks();
	workspace.remove();
});

describe('codegen', () => {
	it.each([
		['node', 'export class ApolloWrapper'],
		['react', 'export function usecurrentUserQuery'],
	] as const)('writes the %s preset', async (preset, expected) => {
		await expect(executor({ ...OPTIONS, preset }, workspace)).resolves.toEqual({ success: true });
		expect(errors).toEqual([]);
		expect(output().startsWith('/* eslint-disable */\n')).toBe(true);
		expect(output()).toContain(expected);
		expect(output()).toContain("import type { TypedDocumentNode as DocumentNode } from '@apollo/client';");
		expect(output()).not.toContain('\r');
	});

	it('keeps operation names whatever the config says', async () => {
		const config = { namingConvention: 'change-case-all#pascalCase', wrapperClassName: 'Api' };
		await expect(executor({ ...OPTIONS, config }, workspace)).resolves.toEqual({ success: true });
		expect(output()).toContain('currentUserQueryVariables');
		expect(output()).toContain('export class Api');
	});

	it.each([
		['an invalid operation', {}, /other/],
		['an unknown preset', { preset: 'angular' }, /Unknown preset/],
		['a missing schema', { schemaFile: 'none.graphql' }, /not found/],
		['a URL as schema', { schemaFile: 'https://example.com/graphql' }, /not found/],
		['a glob outside', { documentsGlob: '../*.graphql' }, /\.\./],
		['an output outside', { outputFile: '../graphql.ts' }, /\.\./],
		['a rejected plugin config', { config: { errorPolicy: 'x' } }, /errorPolicy/],
	])('fails on %s with a message', async (name, change, message) => {
		if (name === 'an invalid operation') workspace.write('src/bad.graphql', 'query Bad { other }\n');
		await expect(executor({ ...OPTIONS, ...change } as ICodegenOptions, workspace)).resolves.toEqual({ success: false });
		expect(errors.join('\n')).toMatch(message);
		expect(existsSync(join(workspace.root, OPTIONS.outputFile))).toBe(false);
	});
});
