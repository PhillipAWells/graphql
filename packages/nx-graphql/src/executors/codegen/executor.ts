import { generate } from '@graphql-codegen/cli';
import type { ExecutorContext } from '@nx/devkit';
import { mkdirSync, statSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';

import { checkWorkspaceGlob, resolveWorkspacePath } from '../../workspace-path.js';

export interface ICodegenOptions {
	schemaFile: string;
	documentsGlob: string;
	outputFile: string;
	preset: 'node' | 'react';
	config?: Record<string, unknown>;
}

const PRESETS = {
	node: '@pawells/graphql-codegen-ts',
	react: '@pawells/graphql-codegen-react',
} as const;

function messageOf(error: unknown): string {
	// Codegen collects the failures of one run in `errors`.
	const { errors, message } = error as { errors?: unknown[]; message?: string };
	if (Array.isArray(errors) && errors.length > 0) return errors.map(messageOf).join('\n');
	return message ?? String(error);
}

async function generateFile({ schemaFile, documentsGlob, outputFile, preset, config }: ICodegenOptions, root: string): Promise<void> {
	if (!Object.hasOwn(PRESETS, preset)) throw new Error(`Unknown preset: ${JSON.stringify(preset)}`);
	const schema = resolveWorkspacePath(root, schemaFile);
	// Codegen would also take a URL or a glob here.
	if (!statSync(schema, { throwIfNoEntry: false })?.isFile()) throw new Error(`Schema file not found: ${schemaFile}`);
	const documents = checkWorkspaceGlob(root, documentsGlob);
	const output = resolveWorkspacePath(root, outputFile);

	const files = (await generate(
		{
			cwd: root,
			silent: true,
			schema: schemaFile,
			documents,
			generates: {
				[outputFile]: { plugins: ['@graphql-codegen/typescript-operations', '@graphql-codegen/typed-document-node', PRESETS[preset]] },
			},
			config: {
				useTypeImports: true,
				documentNodeImport: '@apollo/client#TypedDocumentNode',
				...config,
				namingConvention: 'keep',
			},
			// Resolve the plugins from this package, not from the working directory.
			pluginLoader: (name) => import(name),
		},
		false,
	)) as { content: string }[];

	mkdirSync(dirname(output), { recursive: true });
	writeFileSync(output, `/* eslint-disable */\n${files[0]!.content.replaceAll('\r\n', '\n')}`);
}

export default async function codegenExecutor(
	options: ICodegenOptions,
	context: Pick<ExecutorContext, 'root'>,
): Promise<{ success: boolean }> {
	try {
		await generateFile(options, context.root);
		return { success: true };
	} catch (error) {
		console.error(`codegen failed: ${messageOf(error)}`);
		return { success: false };
	}
}
