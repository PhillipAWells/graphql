import { generate } from '@graphql-codegen/cli';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';
import { describe, expect, it } from 'vitest';

const SCHEMA = readFileSync(new URL('../../../testdata/schema.graphql', import.meta.url), 'utf8');

const DOCUMENTS = `
query Me { me }
query Messages($first: Int, $after: String) {
	messages(first: $first, after: $after) {
		edges { cursor node { id text } }
		pageInfo { hasNextPage hasPreviousPage startCursor endCursor }
	}
}
mutation Post($text: String!) { postMessage(text: $text) { id } }
subscription Posted { messagePosted { id text } }
`;

const USAGE = `
import type { ApolloClient } from '@apollo/client';
import { connectionNodes, type IConnection } from '../../src/index.js';
import { ApolloWrapper, type MessagesQuery } from './generated.js';

declare const connection: MessagesQuery['messages'];
export const accepted: IConnection<{ id: string; text: string }> = connection;
export const texts: string[] = connectionNodes(connection).map((node) => node.text);

declare const client: ApolloClient;
export const post = () => new ApolloWrapper(client).mutations.Post({ text: 'hi' });
`;

function typeCheck(files: Record<string, string>): string[] {
	const directory = `${fileURLToPath(new URL('.', import.meta.url)).replaceAll('\\', '/')}virtual`;
	const virtual = new Map(Object.entries(files).map(([name, content]) => [`${directory}/${name}`, content]));
	const options: ts.CompilerOptions = {
		strict: true,
		noEmit: true,
		target: ts.ScriptTarget.ES2022,
		lib: ['lib.es2022.d.ts', 'lib.dom.d.ts'],
		module: ts.ModuleKind.ESNext,
		moduleResolution: ts.ModuleResolutionKind.Bundler,
		skipLibCheck: true,
		types: [],
	};
	const host = ts.createCompilerHost(options);
	const { fileExists, readFile, getSourceFile, directoryExists } = host;
	host.directoryExists = (path) => path === directory || directoryExists!.call(host, path);
	host.fileExists = (path) => virtual.has(path) || fileExists.call(host, path);
	host.readFile = (path) => virtual.get(path) ?? readFile.call(host, path);
	host.getSourceFile = (path, version, ...rest) => {
		const content = virtual.get(path);
		return content === undefined ? getSourceFile.call(host, path, version, ...rest) : ts.createSourceFile(path, content, version);
	};
	const program = ts.createProgram([...virtual.keys()], options, host);
	return ts.getPreEmitDiagnostics(program).map((diagnostic) => ts.flattenDiagnosticMessageText(diagnostic.messageText, '\n'));
}

describe('schema vector', () => {
	it('generates a wrapper whose connection type is an IConnection', async () => {
		const [output] = (await generate(
			{
				schema: SCHEMA,
				documents: DOCUMENTS,
				silent: true,
				generates: {
					'generated.ts': { plugins: ['@graphql-codegen/typescript-operations', '@graphql-codegen/typed-document-node', 'wrapper'] },
				},
				config: { namingConvention: 'keep', useTypeImports: true, documentNodeImport: '@apollo/client#TypedDocumentNode' },
				pluginLoader: (name) => import(name === 'wrapper' ? '@pawells/graphql-codegen-ts' : name),
			},
			false,
		)) as { content: string }[];
		expect(typeCheck({ 'generated.ts': output!.content, 'usage.ts': USAGE })).toEqual([]);
	});
});
