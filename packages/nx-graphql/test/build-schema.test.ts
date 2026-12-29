import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import executor, { runProcess, type IBuildSchemaOptions } from '../src/executors/build-schema/executor.js';
import { createWorkspace } from './workspace.js';

let workspace: ReturnType<typeof createWorkspace>;
let errors: string[];

const OPTIONS: IBuildSchemaOptions = { cargoPackage: 'demo-server', example: 'demo', outputFile: 'schema/schema.graphql' };
const SDL = 'type Query {\n  me: String!\n}\n';
const output = () => readFileSync(join(workspace.root, OPTIONS.outputFile), 'utf8');
const runner = (stdout = SDL) => vi.fn(async () => stdout);

beforeEach(() => {
	workspace = createWorkspace();
	errors = [];
	vi.spyOn(console, 'error').mockImplementation((message: string) => void errors.push(message));
});

afterEach(() => {
	vi.restoreAllMocks();
	workspace.remove();
});

describe('build-schema', () => {
	it('runs cargo with an argument array and writes LF line endings', async () => {
		const run = runner(SDL.replaceAll('\n', '\r\n'));
		await expect(executor(OPTIONS, workspace, run)).resolves.toEqual({ success: true });
		expect(run).toHaveBeenCalledWith('cargo', ['run', '--quiet', '--locked', '-p', 'demo-server', '--example', 'demo'], workspace.root);
		expect(output()).toBe(SDL);
	});

	it('passes a binary, features and program arguments', async () => {
		const run = runner();
		const options = { ...OPTIONS, example: undefined, bin: 'api', features: ['jwt', 'dep/x'], args: ['--sdl'] };
		await executor(options, workspace, run);
		expect(run.mock.calls[0]).toEqual([
			'cargo',
			['run', '--quiet', '--locked', '-p', 'demo-server', '--bin', 'api', '--features', 'jwt,dep/x', '--', '--sdl'],
			workspace.root,
		]);
	});

	it.each([
		['both bin and example', { bin: 'api' }],
		['neither bin nor example', { example: undefined }],
		['an option as package name', { cargoPackage: '--config=x' }],
		['a shell character in a name', { example: 'demo;rm' }],
		['an empty name', { example: '' }],
		['a bad feature', { features: ['a b'] }],
		['an output outside the workspace', { outputFile: '../schema.graphql' }],
	])('rejects %s without running cargo', async (_name, change) => {
		const run = runner();
		await expect(executor({ ...OPTIONS, ...change }, workspace, run)).resolves.toEqual({ success: false });
		expect(run).not.toHaveBeenCalled();
	});

	it('writes nothing when the output is not a schema', async () => {
		await expect(executor(OPTIONS, workspace, runner('Compiling...'))).resolves.toEqual({ success: false });
		expect(existsSync(join(workspace.root, OPTIONS.outputFile))).toBe(false);
		expect(errors[0]).toMatch(/did not print a GraphQL schema/);
	});

	it('reports a failed program', async () => {
		const run = () => Promise.reject(new Error('cargo failed: boom'));
		await expect(executor(OPTIONS, workspace, run)).resolves.toEqual({ success: false });
		expect(errors).toEqual(['build-schema failed: cargo failed: boom']);
	});

	it('check passes on an equal file, also with CRLF', async () => {
		workspace.write(OPTIONS.outputFile, SDL.replaceAll('\n', '\r\n'));
		await expect(executor({ ...OPTIONS, check: true }, workspace, runner())).resolves.toEqual({ success: true });
		expect(output()).toContain('\r\n');
	});

	it.each([
		['a different', 'type Query { other: Int }\n'],
		['a missing', undefined],
	])('check fails on %s file and writes nothing', async (_name, current) => {
		if (current) workspace.write(OPTIONS.outputFile, current);
		await expect(executor({ ...OPTIONS, check: true }, workspace, runner())).resolves.toEqual({ success: false });
		if (current) expect(output()).toBe(current);
		else expect(existsSync(join(workspace.root, OPTIONS.outputFile))).toBe(false);
		expect(errors[0]).toMatch(/out of date/);
	});
});

describe('runProcess', () => {
	it('passes arguments literally and returns standard output', async () => {
		const script = 'process.stdout.write(process.argv[1])';
		await expect(runProcess(process.execPath, ['-e', script, 'a && b $(c)'], process.cwd())).resolves.toBe('a && b $(c)');
	});

	it('rejects with standard error', async () => {
		const script = 'process.stderr.write("boom"); process.exit(1)';
		await expect(runProcess(process.execPath, ['-e', script], process.cwd())).rejects.toThrow(/boom/);
	});
});
