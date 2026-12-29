import type { ExecutorContext } from '@nx/devkit';
import { buildSchema } from 'graphql';
import { execFile } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';

import { resolveWorkspacePath } from '../../workspace-path.js';

export interface IBuildSchemaOptions {
	cargoPackage: string;
	/** Set exactly one of `bin` and `example`. */
	bin?: string;
	example?: string;
	/** Arguments for the program. */
	args?: string[];
	features?: string[];
	outputFile: string;
	/** Fail on a difference and write nothing. */
	check?: boolean;
}

/** Runs a program without a shell and returns its standard output. */
export type ProcessRunner = (command: string, args: string[], cwd: string) => Promise<string>;

const NAME = /^[A-Za-z0-9_][A-Za-z0-9_-]*$/;
const FEATURE = /^[A-Za-z0-9_][A-Za-z0-9_+./-]*$/;

export const runProcess: ProcessRunner = (command, args, cwd) =>
	new Promise((resolve, reject) => {
		execFile(command, args, { cwd, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 }, (error, stdout, stderr) => {
			if (error) reject(new Error(`${command} failed: ${stderr.trim() || error.message}`));
			else resolve(stdout);
		});
	});

function cargoArguments({ cargoPackage, bin, example, args = [], features = [] }: IBuildSchemaOptions): string[] {
	if ((bin === undefined) === (example === undefined)) throw new Error('Set exactly one of bin and example');
	const [flag, target] = bin === undefined ? ['--example', example!] : ['--bin', bin];
	for (const name of [cargoPackage, target]) {
		if (!NAME.test(name)) throw new Error(`Invalid Cargo name: ${JSON.stringify(name)}`);
	}
	for (const feature of features) {
		if (!FEATURE.test(feature)) throw new Error(`Invalid Cargo feature: ${JSON.stringify(feature)}`);
	}
	return [
		'run',
		'--quiet',
		'--locked',
		'-p',
		cargoPackage,
		flag!,
		target!,
		...(features.length ? ['--features', features.join(',')] : []),
		...(args.length ? ['--', ...args] : []),
	];
}

const withLineFeeds = (text: string): string => text.replaceAll('\r\n', '\n');

async function buildSchemaFile(options: IBuildSchemaOptions, root: string, run: ProcessRunner): Promise<void> {
	const output = resolveWorkspacePath(root, options.outputFile);
	const sdl = `${withLineFeeds(await run('cargo', cargoArguments(options), root)).trimEnd()}\n`;
	try {
		buildSchema(sdl);
	} catch (cause) {
		throw new Error(`The program did not print a GraphQL schema: ${(cause as Error).message}`, { cause });
	}
	if (options.check) {
		let current: string | undefined;
		try {
			current = withLineFeeds(readFileSync(output, 'utf8'));
		} catch (error) {
			if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error;
		}
		if (current !== sdl) throw new Error(`${options.outputFile} is out of date. Run build-schema without check.`);
		return;
	}
	mkdirSync(dirname(output), { recursive: true });
	writeFileSync(output, sdl);
}

export default async function buildSchemaExecutor(
	options: IBuildSchemaOptions,
	context: Pick<ExecutorContext, 'root'>,
	run: ProcessRunner = runProcess,
): Promise<{ success: boolean }> {
	try {
		await buildSchemaFile(options, context.root, run);
		return { success: true };
	} catch (error) {
		console.error(`build-schema failed: ${(error as Error).message}`);
		return { success: false };
	}
}
